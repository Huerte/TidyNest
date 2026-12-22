# TidyNest on Android

You need **Android 7 or newer**.

## Install

1. On your phone, download **[TidyNest.apk](https://github.com/Huerte/TidyNest/releases/latest/download/TidyNest.apk)**.
2. Open it. If Android asks, allow your browser to install apps for this once.
3. Open TidyNest and tap **Allow access**. Switch on **Allow access to manage all files**, then go back.

TidyNest needs that to find, tidy, zip and clean. Nothing leaves your phone.

## Around the app

- The bar at the bottom has **Home**, **Tidy**, **Find** and **Clean**. **Back** goes one step at a time: out of a list or a result, then to the page you came from. A page keeps your place when you switch away; tap its tab again to start over.
- **Zip and unzip** is on Home, under **Get space back**.
- The two buttons at the top of Home are the **menu** (text size, colours, the bin and GitHub) and a cup that opens [the coffee page](https://ko-fi.com/huerte), if you want to say thanks.
- Long lists show the first three. Tap **See more** for the rest.

## What is the same

Find, tidy with undo, clean, the same file saved twice, zip and unzip, old things worth zipping, and the storage picture on Home.

## What is different

| | On a phone |
|---|---|
| **The bin** | Android has no Recycle Bin for files, so TidyNest keeps its own. Open it from the **menu**, at the top of Home. It takes space until you empty it. |
| **Cache of all apps** | Android 8 and newer: **Clean > Cache of all apps**. [How it works](#cache-of-all-apps) |
| **rar files** | Cannot be unzipped. zip, 7z and tar can. |
| **Shrink** and the keyboard shortcut | Windows only |

## Cache of all apps

Android lets no app empty another app's cache. Only you can, in the phone's settings, one app at a time. TidyNest can press those buttons for you.

1. Tap **Clean**, then **Cache of all apps**.
2. The first time, tap **Allow** and switch TidyNest on, so it can see how big each cache is.
3. Untick any app you want to leave (or use **Select all**), then tap **Clear**.
4. The first time, switch on the **TidyNest** cache helper when asked. It is under **Accessibility**, often below **Downloaded apps**.
5. Tap **Clear** again and leave the phone alone while Settings opens each app in turn. **Stop** ends it.

It takes about a second per app. At the end TidyNest measures again and shows what was really freed. Home counts what was freed under **Cleaned by you**. Android keeps a little for some apps, such as browsers, even when you press **Clear cache** yourself, and apps make some cache again when you use them.

**What the helper can do.** Android warns that an accessibility service can see your screen and press buttons. TidyNest only looks at the Settings app, only presses **Storage** and **Clear cache**, and only after you tap **Clear**. It never presses **Clear storage**. You can switch it off again at any time.

- If the switch is greyed out, open the phone's **Settings > Apps > TidyNest**, tap the three dots and choose **Allow restricted settings**. Android 13 and newer ask this of apps not installed from an app store.
- Android 17 can block the helper while **Advanced Protection** is on. The rest of TidyNest still works.
- Settings looks different from phone to phone. If an app could not be cleared, TidyNest lists it with an **Open** button.
